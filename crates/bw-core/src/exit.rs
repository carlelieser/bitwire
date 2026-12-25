//! How `bitwired` ends when it refuses to start, so the shell can tell why
//! without reading what it printed, and the line it prints first for a
//! client to read the refusal by.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// What starts the line [`Refused`] is written on.
const MARK: &str = "bitwired: refused: ";
/// The longest reason the marked line holds, in characters; a longer one is
/// cut there and ends with `…`. Encoded, at most 6 bytes a character, the
/// line stays within the 8 KiB of stderr a client keeps.
pub const REASON_CAP: usize = 1024;

/// Another engine holds the data folder.
pub const ALREADY_RUNNING: u8 = 3;
/// The database was written by a newer engine. `EX_DATAERR` of `sysexits.h`.
pub const NEWER_DATABASE: u8 = 65;
/// A settings layer holds a value the engine refuses (ARCHITECTURE §12.4).
/// `EX_CONFIG` of `sysexits.h`; it is not `bitwire`'s `4`, checksum mismatch.
pub const INVALID_SETTINGS: u8 = 78;
/// The managed policy cannot be read or holds a value the engine refuses
/// (ARCHITECTURE §12.4). Not a `sysexits.h` code; it follows `EX_CONFIG`, as
/// the person to act is an administrator, not the user.
pub const INVALID_POLICY: u8 = 79;
/// The data folder, or a link anywhere on its path, belongs to another
/// user (ARCHITECTURE §9.1): the folder itself or the link its path ends
/// in, or a link on the way to it, which the marked line tells by its
/// depth ([`Refusal::ForeignLinkAbove`]). Not a `sysexits.h` code, as are the
/// two after it.
pub const DATA_FOLDER_FOREIGN: u8 = 80;
/// The data folder could not be read or made private to the user.
pub const DATA_FOLDER_NOT_PRIVATE: u8 = 81;
/// The data folder's drive keeps no owner or access settings, or the link
/// its path ends in has no owner.
pub const DATA_FOLDER_UNKEPT: u8 = 82;
/// Others could change the data folder: they could write in it when it was
/// found, or a folder above it lets them replace it. Also `config.toml` or
/// Bitwire's own folder for it, marked with [`Target::Config`] (A-167).
pub const OTHERS_CAN_CHANGE: u8 = 83;
/// The data folder's path is not valid Unicode (UTF-8; on Windows, it holds
/// an unpaired surrogate): a copy of it as text would name another folder,
/// so the engine refuses it before it touches anything (#450).
pub const DATA_FOLDER_PATH_NOT_UNICODE: u8 = 84;

mod others;

pub use others::{Part, Target};

/// A refused start, told by its exit status alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    AlreadyRunning,
    NewerDatabase,
    InvalidSettings,
    /// `config.toml` holds the value refused, or is not TOML, so setting it
    /// aside lets the engine start. It ends with [`INVALID_SETTINGS`], so
    /// only the marked line tells it from [`Refusal::InvalidSettings`].
    InvalidConfigFile,
    InvalidPolicy,
    DataFolderForeign,
    /// A link on the way to the data folder, above it, is another user's.
    /// It ends with [`DATA_FOLDER_FOREIGN`], so only the marked line tells
    /// it from [`Refusal::DataFolderForeign`], and tells where the link is
    /// by [`Refused::depth`] (P-134).
    ForeignLinkAbove,
    DataFolderNotPrivate,
    DataFolderUnkept,
    OthersCanChange,
    /// The data folder's path, or a folder on the way to it, is not valid
    /// Unicode (#450). The marked line and the stderr name no path.
    DataFolderPathNotUnicode,
    /// A kind a newer `bitwired` writes that this version does not know.
    #[serde(other)]
    Unknown,
}

impl Refusal {
    /// The refusal `bitwired` ends with `status` for; none for any other status.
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
            _ => None,
        }
    }

    /// What a person reads for a refused data folder, in the Product
    /// owner's words (P-83, P-114, P-134): `path` is the folder the client
    /// asked for, which the engine's stderr does not name, and `marked` the
    /// refusal the engine marked, whose reason the sentence names, and the
    /// link rebuilt from `path` by its depth. None for any other refusal.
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
                | Self::Unknown,
                _,
            ) => {
                return None;
            }
        })
    }
}

/// Why `bitwired` refused to start: the line it writes first on stderr,
/// before its notices and warnings, so a client reads it by its place and
/// never takes another line for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// None for a refusal no exit status tells apart.
    pub kind: Option<Refusal>,
    /// What others could change, for a refusal that is not of the data
    /// folder; it carries no path (A-140).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// Which part of the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// The reason only, such as the setting and the rule it breaks.
    pub reason: String,
    /// Where the link at fault is, for [`Refusal::ForeignLinkAbove`]: how
    /// many parts of the data folder's absolute path, as given and before
    /// any link is resolved, lie between the folder and the link. A count,
    /// not a path, as stderr may be a log (A-140): the client rebuilds the
    /// link from the folder it asked for (P-134).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<usize>,
}

impl Refused {
    /// A refusal of `kind` for `reason`, of the data folder when it is one.
    pub fn new(kind: Option<Refusal>, reason: impl Into<String>) -> Self {
        Self {
            kind,
            target: None,
            part: None,
            reason: reason.into(),
            depth: None,
        }
    }

    /// The marked line, without its line break: one line whatever the
    /// reason holds, as the encoding escapes its line breaks, with the
    /// reason cut to [`REASON_CAP`].
    pub fn line(&self) -> String {
        let capped = Self {
            reason: capped(&self.reason),
            ..*self
        };
        let fields = serde_json::to_string(&capped).expect("a refusal always encodes");
        format!("{MARK}{fields}")
    }

    /// The link at fault, rebuilt from `folder`, the data folder asked for,
    /// by its depth; none without one, or past the path's root.
    pub fn link_above<'a>(&self, folder: &'a Path) -> Option<&'a Path> {
        let depth = self.depth.filter(|depth| *depth > 0)?;
        folder.ancestors().nth(depth)
    }

    /// The refusal `said` opens with, and what it said after it; none, and
    /// all of `said`, when its first line is not the marked one.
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
