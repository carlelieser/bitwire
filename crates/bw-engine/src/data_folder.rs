//! The data folder is made owner-only before anything else is touched. A
//! refusal names the folder by its role and code, never a path, as stderr
//! may be a log.

use std::io;
use std::path::Path;

use bw_core::exit::{self, Refusal as Code, Refused};
use bw_core::location::{self, Surroundings};
use bw_private::{Folder, Refusal};

use crate::{EngineConfig, StartError};

pub(crate) const REPAIRED: &str = "made its data folder private to this account";

#[derive(Debug)]
pub enum FolderRefusal {
    ForeignOwner,
    /// A link this many parts above it belongs to another user.
    ForeignLinkAbove(usize),
    NotPrivate(io::Error),
    /// Its volume keeps no owners, modes or access lists, or the link its
    /// path ends in has no owner.
    NotKept,
    /// Others could change it: they could write in it when it was found,
    /// or a folder above it lets them replace it.
    OthersCanChange,
    /// No text of a path that is not valid Unicode names the same folder.
    PathNotUnicode,
}

impl FolderRefusal {
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::ForeignOwner | Self::ForeignLinkAbove(_) => exit::DATA_FOLDER_FOREIGN,
            Self::NotPrivate(_) => exit::DATA_FOLDER_NOT_PRIVATE,
            Self::NotKept => exit::DATA_FOLDER_UNKEPT,
            Self::OthersCanChange => exit::OTHERS_CAN_CHANGE,
            Self::PathNotUnicode => exit::DATA_FOLDER_PATH_NOT_UNICODE,
        }
    }

    pub(crate) fn code(&self) -> Code {
        match self {
            Self::ForeignOwner => Code::DataFolderForeign,
            Self::ForeignLinkAbove(_) => Code::ForeignLinkAbove,
            Self::NotPrivate(_) => Code::DataFolderNotPrivate,
            Self::NotKept => Code::DataFolderUnkept,
            Self::OthersCanChange => Code::OthersCanChange,
            Self::PathNotUnicode => Code::DataFolderPathNotUnicode,
        }
    }

    pub(crate) fn reason(&self) -> String {
        match self {
            Self::ForeignOwner => "it belongs to another user of this computer".to_owned(),
            Self::ForeignLinkAbove(_) => "a link on the way to it is another user's".to_owned(),
            Self::NotPrivate(error) => error.to_string(),
            Self::NotKept => "its drive can't keep it private to this account".to_owned(),
            Self::OthersCanChange => "other people on this computer can change it".to_owned(),
            Self::PathNotUnicode => "its path is not valid Unicode".to_owned(),
        }
    }

    /// Names the link at fault by its depth, never its path, for the client to
    /// rebuild from the folder it asked for.
    pub(crate) fn marked(&self) -> Refused {
        let depth = match self {
            Self::ForeignLinkAbove(depth) => Some(*depth),
            _ => None,
        };
        Refused {
            depth,
            ..Refused::new(Some(self.code()), self.reason())
        }
    }

    pub(crate) fn role_text(&self) -> String {
        let code = match self {
            Self::ForeignOwner => "data_folder_foreign",
            Self::ForeignLinkAbove(_) => "foreign_link_above",
            Self::NotPrivate(_) => "data_folder_not_private",
            Self::NotKept => "data_folder_unkept",
            Self::OthersCanChange => "others_can_change",
            Self::PathNotUnicode => "data_folder_path_not_unicode",
        };
        format!("the data folder is refused ({code}): {}", self.reason())
    }

    pub(crate) fn sentence(&self, path: &Path) -> String {
        self.code()
            .data_folder_sentence(path, Some(&self.marked()))
            .expect("a data folder's code has its sentence")
    }
}

pub(crate) fn folder_refusal(refusal: Refusal) -> Result<FolderRefusal, io::Error> {
    match refusal {
        Refusal::NotMade(error) => Err(error),
        Refusal::ForeignOwner => Ok(FolderRefusal::ForeignOwner),
        Refusal::ForeignLinkAbove { depth, .. } => Ok(FolderRefusal::ForeignLinkAbove(depth)),
        Refusal::NotPrivate(error) => Ok(FolderRefusal::NotPrivate(error)),
        Refusal::NotKept => Ok(FolderRefusal::NotKept),
        Refusal::OthersCanChange => Ok(FolderRefusal::OthersCanChange),
    }
}

/// Uses the folder's resolved path from then on, so a link re-pointed after
/// the check is not followed. The home folder is resolved too, so the log
/// still writes a folder in it as `~`.
pub(crate) fn checked(config: EngineConfig) -> Result<(Folder, EngineConfig), StartError> {
    refuse_unreadable_path(&config)?;
    refuse_relative(&config)?;
    let asked = config.roots().data();
    let ensured = bw_private::ensure_dir_private(config.data_dir()).map_err(|refusal| {
        let path = asked.clone();
        match folder_refusal(refusal) {
            Ok(refusal) => StartError::DataFolder { path, refusal },
            Err(source) => StartError::DataFolderNotMade { path, source },
        }
    })?;
    let surroundings = Surroundings {
        config_dir: (config.config_dir() != config.data_dir()).then(|| config.config_dir().to_path_buf()),
        listening: Some(config.endpoint().clone()),
        ..Surroundings::default()
    };
    let location = location::locate(&surroundings, Some(&ensured.path)).expect("a data folder is a location");
    let home = config
        .home
        .clone()
        .resolved_by(|home| std::fs::canonicalize(home).ok());
    Ok((
        ensured.folder,
        EngineConfig {
            location,
            home,
            ..config
        },
    ))
}

/// A stored or logged copy of a path that is not valid Unicode would point
/// to another folder, so it is refused before anything is made or walked.
fn refuse_unreadable_path(config: &EngineConfig) -> Result<(), StartError> {
    match config.data_dir().to_str() {
        Some(_) => Ok(()),
        None => Err(StartError::DataFolder {
            path: config.roots().data(),
            refusal: FolderRefusal::PathNotUnicode,
        }),
    }
}

/// A relative path would resolve against the engine's working folder,
/// never the client's.
fn refuse_relative(config: &EngineConfig) -> Result<(), StartError> {
    let folders = [
        ("the data folder", config.data_dir()),
        ("the config folder", config.config_dir()),
    ];
    match folders.into_iter().find(|(_, path)| !path.is_absolute()) {
        Some((role, _)) => Err(StartError::Settings(format!("{role} is not an absolute path"))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "/home/me/.local/share/bitwire";

    fn refused(refusal: Refusal) -> StartError {
        bw_private_refused(refusal).expect("a data folder refusal")
    }

    fn bw_private_refused(refusal: Refusal) -> Option<StartError> {
        folder_refusal(refusal)
            .ok()
            .map(|refusal| StartError::DataFolder {
                path: EngineConfig::for_data_dir(PATH.into()).roots().data(),
                refusal,
            })
    }

    fn denied() -> io::Error {
        io::Error::from_raw_os_error(13)
    }

    #[test]
    fn each_refusal_is_worded_by_its_own_sentence_and_code() {
        let reason = denied().to_string();
        let table = [
            (
                Refusal::ForeignOwner,
                exit::DATA_FOLDER_FOREIGN,
                "the data folder is refused (data_folder_foreign): it belongs to another user of this computer".to_owned(),
                format!("Bitwire can't use its data folder, {PATH}, because it belongs to another user of this computer."),
            ),
            (
                Refusal::NotPrivate(denied()),
                exit::DATA_FOLDER_NOT_PRIVATE,
                format!("the data folder is refused (data_folder_not_private): {reason}"),
                format!("Bitwire didn't start because it couldn't make its data folder, {PATH}, private to your account: {reason}."),
            ),
            (
                Refusal::NotKept,
                exit::DATA_FOLDER_UNKEPT,
                "the data folder is refused (data_folder_unkept): its drive can't keep it private to this account".to_owned(),
                format!("Bitwire didn't start because its data folder, {PATH}, is on a drive that can't keep it private to your account. Choose a folder on another drive."),
            ),
            (
                Refusal::OthersCanChange,
                exit::OTHERS_CAN_CHANGE,
                "the data folder is refused (others_can_change): other people on this computer can change it".to_owned(),
                format!("Bitwire didn't start because other people on this computer can change its data folder, {PATH}. Choose a folder inside your home folder, or have its permissions set so only your account can change it."),
            ),
        ];
        for (refusal, status, logged, shown) in table {
            let error = refused(refusal);
            assert_eq!(error.exit_code(), status, "{error:?}");
            assert_eq!(error.to_string(), logged);
            assert_eq!(error.for_stderr(false), logged);
            assert_eq!(error.for_stderr(true), shown);
            assert_eq!(error.refused().kind, Code::of_status(i32::from(status)));
        }
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_the_systems_error() {
        assert!(bw_private_refused(Refusal::NotMade(denied())).is_none());
    }

    /// Neither piped line names a path; the client rebuilds the link's path
    /// from its depth.
    #[test]
    fn a_link_of_another_users_above_is_marked_by_its_kind_and_depth() {
        let link = Path::new("/home/me/.local");
        let error = refused(Refusal::ForeignLinkAbove {
            link: link.to_path_buf(),
            depth: 2,
        });

        let line = error.refused().line();
        let read = Refused::read(&line).0.expect("the line reads back");

        assert_eq!(error.exit_code(), exit::DATA_FOLDER_FOREIGN);
        assert_eq!((read.kind, read.depth), (Some(Code::ForeignLinkAbove), Some(2)));
        assert_eq!(
            read.link_above(Path::new(PATH)),
            Some(link),
            "rebuilt from the folder asked for"
        );
        let piped = format!("{line}\n{}", error.for_stderr(false));
        assert!(!piped.contains('/'), "{piped}");
        assert_eq!(
            error.for_stderr(false),
            "the data folder is refused (foreign_link_above): a link on the way to it is another user's"
        );
        assert_eq!(
            error.for_stderr(true),
            format!(
                "Bitwire can't use its data folder, {PATH}, because /home/me/.local, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed."
            )
        );
    }

    #[test]
    fn stderr_that_is_no_terminal_names_no_path() {
        let error = refused(Refusal::ForeignOwner);

        assert!(!error.for_stderr(false).contains(PATH));
        assert!(!error.refused().line().contains(PATH));
        assert!(error.for_stderr(true).contains(PATH));
    }
}
