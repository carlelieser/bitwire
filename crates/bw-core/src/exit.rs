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
/// The data folder, or the link its path ends in, belongs to another user
/// (ARCHITECTURE §9.1). Not a `sysexits.h` code, as are the two after it.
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
    DataFolderNotPrivate,
    DataFolderUnkept,
    OthersCanChange,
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
            _ => None,
        }
    }

    /// What a person reads for a refused data folder, in the Product
    /// owner's words (P-83, P-114): `path` is the folder the client asked for,
    /// which the engine's stderr does not name, and `reason` the marked
    /// reason. None for any other refusal.
    pub fn data_folder_sentence(self, path: &Path, reason: &str) -> Option<String> {
        let path = path.display();
        Some(match self {
            Self::DataFolderForeign => {
                format!(
                    "Bitwire can't use its data folder, {path}, because it belongs to another user of this computer."
                )
            }
            Self::DataFolderNotPrivate => format!(
                "Bitwire didn't start because it couldn't make its data folder, {path}, private to your account: {reason}."
            ),
            Self::DataFolderUnkept => format!(
                "Bitwire didn't start because its data folder, {path}, is on a drive that can't keep it private to your account. Choose a folder on another drive."
            ),
            Self::OthersCanChange => format!(
                "Bitwire didn't start because other people on this computer can change its data folder, {path}. Choose a folder inside your home folder, or have its permissions set so only your account can change it."
            ),
            Self::AlreadyRunning
            | Self::NewerDatabase
            | Self::InvalidSettings
            | Self::InvalidConfigFile
            | Self::InvalidPolicy
            | Self::Unknown => {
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
}

impl Refused {
    /// A refusal of `kind` for `reason`, of the data folder when it is one.
    pub fn new(kind: Option<Refusal>, reason: impl Into<String>) -> Self {
        Self {
            kind,
            target: None,
            part: None,
            reason: reason.into(),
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
mod tests {
    use super::*;

    #[test]
    fn each_refusal_is_told_by_its_status() {
        assert_eq!(Refusal::of_status(3), Some(Refusal::AlreadyRunning));
        assert_eq!(Refusal::of_status(65), Some(Refusal::NewerDatabase));
        assert_eq!(Refusal::of_status(78), Some(Refusal::InvalidSettings));
        assert_eq!(Refusal::of_status(79), Some(Refusal::InvalidPolicy));
        assert_eq!(Refusal::of_status(80), Some(Refusal::DataFolderForeign));
        assert_eq!(Refusal::of_status(81), Some(Refusal::DataFolderNotPrivate));
        assert_eq!(Refusal::of_status(82), Some(Refusal::DataFolderUnkept));
        assert_eq!(Refusal::of_status(83), Some(Refusal::OthersCanChange));
        assert_eq!(Refusal::of_status(84), None);
        assert_eq!(Refusal::of_status(1), None);
        assert_eq!(Refusal::of_status(-1), None);
    }

    #[test]
    fn a_refused_data_folder_is_worded_with_the_folder_the_client_asked_for() {
        let path = Path::new("/home/me/.local/share/bitwire");
        let sentence =
            |refusal: Refusal| refusal.data_folder_sentence(path, "Permission denied (os error 13)");

        let table = [
            (
                Refusal::DataFolderForeign,
                "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer.",
            ),
            (
                Refusal::DataFolderNotPrivate,
                "Bitwire didn't start because it couldn't make its data folder, /home/me/.local/share/bitwire, private to your account: Permission denied (os error 13).",
            ),
            (
                Refusal::DataFolderUnkept,
                "Bitwire didn't start because its data folder, /home/me/.local/share/bitwire, is on a drive that can't keep it private to your account. Choose a folder on another drive.",
            ),
            (
                Refusal::OthersCanChange,
                "Bitwire didn't start because other people on this computer can change its data folder, /home/me/.local/share/bitwire. Choose a folder inside your home folder, or have its permissions set so only your account can change it.",
            ),
        ];
        for (refusal, expected) in table {
            assert_eq!(sentence(refusal).as_deref(), Some(expected), "{refusal:?}");
        }
        assert_eq!(sentence(Refusal::InvalidSettings), None);
    }

    #[test]
    fn a_data_folder_refusal_is_marked_by_its_code() {
        let line = |kind| Refused::new(Some(kind), "").line();

        assert!(line(Refusal::DataFolderUnkept).contains("\"kind\":\"data_folder_unkept\""));
        assert!(line(Refusal::OthersCanChange).contains("\"kind\":\"others_can_change\""));
    }

    fn settings(reason: &str) -> Refused {
        Refused::new(Some(Refusal::InvalidSettings), reason)
    }

    #[test]
    fn a_refusal_is_read_from_the_first_line_only() {
        let refused = settings("config.toml: line 1\n  per_jobs is not a setting");
        let said = format!("{}\nbitwired: warning: x\n", refused.line());
        let late = format!(
            "bitwired: notice: /a/config.toml is not read\n{}\n",
            refused.line()
        );

        assert_eq!(Refused::read(&said), (Some(refused), "bitwired: warning: x\n"));
        assert_eq!(Refused::read(&late), (None, late.as_str()));
        assert_eq!(Refused::read("bitwired: invalid settings: x\n").0, None);
    }

    #[test]
    fn a_reason_that_holds_a_marked_line_stays_inside_its_own() {
        let forged = Refused::new(Some(Refusal::NewerDatabase), "forged");
        let refused = settings(&format!("x\n{}\n", forged.line()));
        let said = format!(
            "{}\nbitwired: invalid settings: {}\n",
            refused.line(),
            refused.reason
        );

        assert!(!refused.line().contains('\n'), "{}", refused.line());
        assert_eq!(Refused::read(&said).0, Some(refused));
    }

    #[test]
    fn a_long_reason_is_cut_so_its_line_stays_within_what_a_client_keeps() {
        let refused = settings(&"\u{1}".repeat(100_000));

        let line = refused.line();

        assert!(line.len() <= 8 * 1024, "{} bytes", line.len());
        let read = Refused::read(&line).0.expect("the line reads back");
        assert_eq!(read.kind, Some(Refusal::InvalidSettings));
        assert_eq!(read.reason, format!("{}…", "\u{1}".repeat(REASON_CAP)));
    }

    #[test]
    fn a_kind_this_version_does_not_know_keeps_its_reason() {
        let said = "bitwired: refused: {\"kind\":\"disk_full\",\"reason\":\"/d: no space\"}\n";

        let read = Refused::read(said).0.expect("a refusal");

        assert_eq!(read.kind, Some(Refusal::Unknown));
        assert_eq!(read.reason, "/d: no space");
    }
}
