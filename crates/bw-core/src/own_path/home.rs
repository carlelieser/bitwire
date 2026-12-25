use std::fmt;
use std::path::{Path, PathBuf};

/// Boxed, as every own path holds it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Home(Option<Box<Told>>);

#[derive(Clone, PartialEq, Eq)]
struct Told {
    given: PathBuf,
    resolved: Option<PathBuf>,
}

impl Home {
    pub fn new(path: Option<PathBuf>) -> Self {
        let told = path.filter(|path| is_folder(path)).map(|given| Told {
            given,
            resolved: None,
        });
        Self(told.map(Box::new))
    }

    /// The caller resolves the path: this crate reads no file.
    #[must_use]
    pub fn resolved_by(mut self, resolve: impl FnOnce(&Path) -> Option<PathBuf>) -> Self {
        if let Some(told) = self.0.as_deref_mut() {
            told.resolved = resolve(&told.given).filter(|path| is_folder(path));
        }
        self
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &Path> {
        self.0
            .iter()
            .flat_map(|told| std::iter::once(told.given.as_path()).chain(told.resolved.as_deref()))
    }
}

fn is_folder(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .any(|part| matches!(part, std::path::Component::Normal(_)))
}

impl fmt::Debug for Home {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Home(..)")
    }
}
