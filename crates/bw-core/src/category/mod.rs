//! Categories (FEATURES F-3.3): file-type classes a job is sorted into by
//! its name's extension, else by the media type its source reports, each
//! with a folder.

mod builtin;

use std::fmt;
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

use crate::filename::sanitize;
use builtin::BUILTINS;

/// The category of a job whose type no category claims.
pub const OTHER: &str = "other";

/// One category: built in, or one a person made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// Stable, so jobs keep it while the name changes.
    pub id: String,
    pub name: String,
    /// Lowercase, without the dot.
    pub extensions: Vec<String>,
    /// Absolute; `None` is the category's name under the download folder.
    pub folder: Option<PathBuf>,
}

/// Every category: the person's first, then the built-in ones, each list
/// in its own order, which is also the order they are matched in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Categories {
    pub builtin: Vec<Category>,
    pub user: Vec<Category>,
}

impl Default for Categories {
    fn default() -> Self {
        Self {
            builtin: builtin_defaults(),
            user: Vec::new(),
        }
    }
}

impl Categories {
    pub fn all(&self) -> impl Iterator<Item = &Category> {
        self.user.iter().chain(&self.builtin)
    }

    pub fn get(&self, id: &str) -> Option<&Category> {
        self.all().find(|category| category.id == id)
    }

    /// The id of the category a file of `name` and `media_type` is in: the
    /// first that lists the name's extension, else the built-in one whose
    /// media types match, else [`OTHER`].
    pub fn assign(&self, name: &str, media_type: Option<&str>) -> &str {
        let extension = extension_of(name);
        let by_extension = extension.and_then(|extension| {
            self.all()
                .find(|category| category.extensions.contains(&extension))
        });
        let by_type = media_type.and_then(builtin_for_type).and_then(|id| self.get(id));
        by_extension.or(by_type).map_or(OTHER, |category| &category.id)
    }

    /// The folder of category `id`: its own, else a folder of its name in
    /// `download_folder`; `None` for an id that is not a category.
    pub fn folder(&self, id: &str, download_folder: &Path) -> Option<PathBuf> {
        let category = self.get(id)?;
        let named = || download_folder.join(sanitize(&category.name));
        Some(category.folder.clone().unwrap_or_else(named))
    }
}

/// What tells a category's default folder apart from another's: its name
/// as a file name, in NFC and case folded, so two names one folder would
/// hold on a file system that ignores case are the same.
pub fn folder_key(name: &str) -> String {
    let folded: String = sanitize(name)
        .chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect();
    folded.nfc().collect()
}

/// The built-in categories as they ship.
pub fn builtin_defaults() -> Vec<Category> {
    BUILTINS
        .iter()
        .map(|builtin| Category {
            id: builtin.id.to_owned(),
            name: builtin.name.to_owned(),
            extensions: builtin
                .extensions
                .iter()
                .map(|&extension| extension.to_owned())
                .collect(),
            folder: None,
        })
        .collect()
}

pub fn is_builtin(id: &str) -> bool {
    BUILTINS.iter().any(|builtin| builtin.id == id)
}

pub fn builtin_ids() -> impl Iterator<Item = &'static str> {
    BUILTINS.iter().map(|builtin| builtin.id)
}

/// The media types built-in category `id` matches; none for an id that
/// is not one.
pub fn builtin_media_types(id: &str) -> &'static [&'static str] {
    BUILTINS
        .iter()
        .find(|builtin| builtin.id == id)
        .map_or(&[], |builtin| builtin.media_types)
}

/// The extension of a file name, lowercase; `None` without one, as for
/// `README` or `.profile`.
fn extension_of(name: &str) -> Option<String> {
    let extension = Path::new(name).extension()?.to_str()?;
    Some(extension.to_ascii_lowercase())
}

/// The built-in category whose media types match `media_type`, which is
/// read without its parameters and in any case.
fn builtin_for_type(media_type: &str) -> Option<&'static str> {
    let essence = media_type.split(';').next()?.trim().to_ascii_lowercase();
    let matches = |pattern: &&str| match pattern.strip_suffix('*') {
        Some(prefix) => essence.starts_with(prefix),
        None => essence == *pattern,
    };
    let builtin = BUILTINS
        .iter()
        .find(|builtin| builtin.media_types.iter().any(matches))?;
    Some(builtin.id)
}

/// The parameter a refused category is given in (`data.field`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryField {
    /// A job's `category` in `job.add`, `job.update`, or `job.list`.
    Category,
    /// The setting `categories.builtin`.
    Builtin,
    /// The setting `categories.user`.
    User,
}

/// Why a category or a list of them was refused, and where: `path` is
/// `category`, or the setting's key and the place in its list, such as
/// `categories.user[1].name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRefusal {
    pub field: CategoryField,
    pub path: String,
    pub reason: String,
}

impl CategoryRefusal {
    /// A job's category that names none.
    pub fn unknown() -> Self {
        Self {
            field: CategoryField::Category,
            path: "category".to_owned(),
            reason: "is not a category".to_owned(),
        }
    }

    /// The same refusal with `prefix`, where the job's options are in the
    /// params, before its path.
    #[must_use]
    pub fn within(mut self, prefix: &str) -> Self {
        self.path = format!("{prefix}.{}", self.path);
        self
    }
}

impl fmt::Display for CategoryRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.path, self.reason)
    }
}

impl std::error::Error for CategoryRefusal {}
