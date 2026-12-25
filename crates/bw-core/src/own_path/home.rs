//! The person's home folder, which the log writes as its mark.

use std::fmt;
use std::path::{Path, PathBuf};

/// The person's home folder, which the log never spells out: as the
/// platform gives it, and the path it resolves to. Boxed, as every own
/// path holds it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Home(Option<Box<Told>>);

/// The home folder's two paths.
#[derive(Clone, PartialEq, Eq)]
struct Told {
    given: PathBuf,
    resolved: Option<PathBuf>,
}

impl Home {
    /// `path`, as the platform gives it (`dirs::home_dir`). One that is not
    /// absolute, or is a root such as `/`, is none: no folder of Bitwire's
    /// is told apart by being under it.
    pub fn new(path: Option<PathBuf>) -> Self {
        let told = path.filter(|path| is_folder(path)).map(|given| Told {
            given,
            resolved: None,
        });
        Self(told.map(Box::new))
    }

    /// The same home, also told by the path `resolve` gives for it, as
    /// `std::fs::canonicalize` does, so a folder named by its resolved
    /// path is still seen to be in it. The caller resolves: this crate
    /// reads no file.
    #[must_use]
    pub fn resolved_by(mut self, resolve: impl FnOnce(&Path) -> Option<PathBuf>) -> Self {
        if let Some(told) = self.0.as_deref_mut() {
            told.resolved = resolve(&told.given).filter(|path| is_folder(path));
        }
        self
    }

    /// Its paths: as given, then resolved.
    pub(super) fn paths(&self) -> impl Iterator<Item = &Path> {
        self.0
            .iter()
            .flat_map(|told| std::iter::once(told.given.as_path()).chain(told.resolved.as_deref()))
    }
}

/// Absolute, and not a root such as `/`.
fn is_folder(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .any(|part| matches!(part, std::path::Component::Normal(_)))
}

/// Never the folder: it names the account.
impl fmt::Debug for Home {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Home(..)")
    }
}
