//! Exit statuses tell a shell why a start was refused without reading the output.

use std::path::Path;

use serde::{Deserialize, Serialize};

const MARK: &str = "bitwired: refused: ";
/// In characters: at up to 6 bytes each, the line fits the 8 KiB of stderr a
/// client keeps.
pub const REASON_CAP: usize = 1024;

pub const ALREADY_RUNNING: u8 = 3;
/// `EX_DATAERR` from `sysexits.h`.
pub const NEWER_DATABASE: u8 = 65;
/// `EX_CONFIG`; not `bitwire`'s `4`, which is a checksum mismatch.
pub const INVALID_SETTINGS: u8 = 78;
/// Follows `EX_CONFIG`, as an administrator, not the user, must act.
pub const INVALID_POLICY: u8 = 79;
/// This and the next two are not `sysexits.h` codes.
pub const DATA_FOLDER_FOREIGN: u8 = 80;
pub const DATA_FOLDER_NOT_PRIVATE: u8 = 81;
pub const DATA_FOLDER_UNKEPT: u8 = 82;
/// Also used for `config.toml` and its folder, marked with [`Target::Config`].
pub const OTHERS_CAN_CHANGE: u8 = 83;
/// A non-UTF-8 path copied as text would name another folder.
pub const DATA_FOLDER_PATH_NOT_UNICODE: u8 = 84;
pub const MIGRATION_FAILED: u8 = 85;

mod others;

pub use others::{Part, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    AlreadyRunning,
    NewerDatabase,
    InvalidSettings,
    /// Shares [`INVALID_SETTINGS`]; only the marked line tells them apart.
    InvalidConfigFile,
    InvalidPolicy,
    DataFolderForeign,
    /// Shares [`DATA_FOLDER_FOREIGN`]; only the marked line tells them apart.
    ForeignLinkAbove,
    DataFolderNotPrivate,
    DataFolderUnkept,
    OthersCanChange,
    DataFolderPathNotUnicode,
    MigrationFailed,
    /// A kind a newer `bitwired` writes that this version does not know.
    #[serde(other)]
    Unknown,
}

impl Refusal {
    pub fn of_status(status: i32) -> Option<Self> {
        let code = u8::try_from(status).ok()?;
        match code {
            ALREADY_RUNNING => Some(Self::AlreadyRunning),
            NEWER_DATABASE => Some(Self::NewerDatabase),
            INVALID_SETTINGS => Some(Self::InvalidSettings),
            INVALID_POLICY => Some(Self::InvalidPolicy),
            DATA_FOLDER_FOREIGN => Some(Self::DataFolderForeign),
            DATA_FOLDER_NOT_PRIVATE => Some(Self::DataFolderNotPrivate),
            DATA_FOLDER_UNKEPT => Some(Self::DataFolderUnkept),
            OTHERS_CAN_CHANGE => Some(Self::OthersCanChange),
            DATA_FOLDER_PATH_NOT_UNICODE => Some(Self::DataFolderPathNotUnicode),
            MIGRATION_FAILED => Some(Self::MigrationFailed),
            _ => None,
        }
    }

    /// Takes the folder the client asked for, as the engine's stderr does not name it.
    pub fn data_folder_sentence(self, path: &Path, marked: Option<&Refused>) -> Option<String> {
        let reason = marked.map_or("", |marked| marked.reason.as_str());
        let link = marked.and_then(|marked| marked.link_above(path));
        let path = path.display();
        Some(match (self, link) {
            (Self::ForeignLinkAbove, Some(link)) => format!(
                "Bitwire can't use its data folder, {path}, because {}, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed.",
                link.display()
            ),
            (Self::DataFolderForeign | Self::ForeignLinkAbove, _) => {
                format!(
                    "Bitwire can't use its data folder, {path}, because it belongs to another user of this computer."
                )
            }
            (Self::DataFolderNotPrivate, _) => format!(
                "Bitwire didn't start because it couldn't make its data folder, {path}, private to your account: {reason}."
            ),
            (Self::DataFolderUnkept, _) => format!(
                "Bitwire didn't start because its data folder, {path}, is on a drive that can't keep it private to your account. Choose a folder on another drive."
            ),
            (Self::OthersCanChange, _) => format!(
                "Bitwire didn't start because other people on this computer can change its data folder, {path}. Choose a folder inside your home folder, or have its permissions set so only your account can change it."
            ),
            (Self::DataFolderPathNotUnicode, _) => {
                "Bitwire didn't start because the name of its data folder, or of a folder on the way to it, has characters Bitwire can't read. Rename that folder, or choose another data folder.".to_owned()
            }
            (
                Self::AlreadyRunning
                | Self::NewerDatabase
                | Self::InvalidSettings
                | Self::InvalidConfigFile
                | Self::InvalidPolicy
                | Self::MigrationFailed
                | Self::Unknown,
                _,
            ) => {
                return None;
            }
        })
    }
}

/// Written first on stderr, so a client reads it by its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    pub kind: Option<Refusal>,
    /// Carries no path, as stderr may be a log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    pub reason: String,
    /// A count, not a path, as stderr may be a log; the client rebuilds the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<usize>,
}

impl Refused {
    pub fn new(kind: Option<Refusal>, reason: impl Into<String>) -> Self {
        Self {
            kind,
            target: None,
            part: None,
            reason: reason.into(),
            depth: None,
        }
    }

    pub fn line(&self) -> String {
        let capped = Self {
            reason: capped(&self.reason),
            ..*self
        };
        let fields = serde_json::to_string(&capped).expect("a refusal always encodes");
        format!("{MARK}{fields}")
    }

    pub fn link_above<'a>(&self, folder: &'a Path) -> Option<&'a Path> {
        let depth = self.depth.filter(|depth| *depth > 0)?;
        folder.ancestors().nth(depth)
    }

    pub fn read(said: &str) -> (Option<Self>, &str) {
        let (first, rest) = said.split_once('\n').unwrap_or((said, ""));
        let fields = first.trim_end().strip_prefix(MARK);
        match fields.and_then(|fields| serde_json::from_str(fields).ok()) {
            Some(refused) => (Some(refused), rest),
            None => (None, said),
        }
    }
}

fn capped(reason: &str) -> String {
    match reason.char_indices().nth(REASON_CAP) {
        Some((end, _)) => format!("{}…", &reason[..end]),
        None => reason.to_owned(),
    }
}

#[cfg(test)]
mod tests;
