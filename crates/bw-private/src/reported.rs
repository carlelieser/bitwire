//! Unix: the owner and the mode the system reports of a path, read by every
//! check in this crate through here. With `test-support` a test may report
//! another owner for one path, or one mode for everything under a folder,
//! so the refusals that need another user, or a volume that keeps no
//! modes, run without root (#553); without it, what the system reports is
//! all there is.

#[cfg(not(feature = "test-support"))]
use std::path::Path;

#[cfg(feature = "test-support")]
pub(crate) use faked::{mode, uid};

#[cfg(not(feature = "test-support"))]
pub(crate) fn uid(_path: &Path, real: u32) -> u32 {
    real
}

#[cfg(not(feature = "test-support"))]
pub(crate) fn mode(_path: &Path, real: u32) -> u32 {
    real
}

#[cfg(feature = "test-support")]
mod faked {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    /// What a test reports in place of the system: owners by path, and
    /// modes by the folder they hold for.
    #[derive(Default)]
    struct Reported {
        owners: HashMap<PathBuf, u32>,
        modes: Vec<(PathBuf, u32)>,
    }

    static REPORTED: Mutex<Option<Reported>> = Mutex::new(None);

    /// `path` itself, its last part unresolved, so a link is named as the
    /// link and the same thing reads the same whichever path reaches it.
    fn named(path: &Path) -> Option<PathBuf> {
        let parent = std::fs::canonicalize(path.parent()?).ok()?;
        Some(parent.join(path.file_name()?))
    }

    fn with<T>(change: impl FnOnce(&mut Reported) -> T) -> T {
        let mut reported = REPORTED.lock().unwrap_or_else(PoisonError::into_inner);
        change(reported.get_or_insert_with(Reported::default))
    }

    pub(crate) fn uid(path: &Path, real: u32) -> u32 {
        let Some(path) = named(path) else {
            return real;
        };
        with(|reported| reported.owners.get(&path).copied().unwrap_or(real))
    }

    pub(crate) fn mode(path: &Path, real: u32) -> u32 {
        let Some(path) = named(path) else {
            return real;
        };
        let held = with(|reported| {
            let under = reported.modes.iter().find(|(root, _)| path.starts_with(root));
            under.map(|(_, mode)| *mode)
        });
        held.map_or(real, |mode| real & !0o7777 | mode)
    }

    /// Reports `uid` as the owner of what is at `path` itself, a link not
    /// followed, in place of the system's.
    pub fn report_owner(path: &Path, uid: u32) {
        let path = named(path).unwrap_or_else(|| path.to_owned());
        with(|reported| reported.owners.insert(path, uid));
    }

    /// Reports `mode` as the permission bits of the folder `root` and of
    /// everything in it, whatever is set: a volume that keeps no modes.
    pub fn keep_no_modes_under(root: &Path, mode: u32) {
        let root = named(root).unwrap_or_else(|| root.to_owned());
        with(|reported| reported.modes.push((root, mode)));
    }
}

/// What tests may report in place of the system (`test-support` only).
#[cfg(feature = "test-support")]
pub mod test_support {
    pub use super::faked::{keep_no_modes_under, report_owner};
}
