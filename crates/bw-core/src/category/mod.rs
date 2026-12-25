mod builtin;
mod kept;

use std::fmt;
use std::path::{Path, PathBuf};

use crate::filename::sanitize;
use crate::folder_rule::FolderRule;
use builtin::BUILTINS;
pub use kept::{FolderKept, FolderKeptReason};

pub const OTHER: &str = "other";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// Stable, so jobs keep it while the name changes.
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
    /// `None`: the category's name under the download folder.
    pub folder: Option<PathBuf>,
}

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

    pub fn assign(&self, name: &str, media_type: Option<&str>) -> &str {
        let extension = extension_of(name);
        let by_extension = extension.and_then(|extension| {
            self.all()
                .find(|category| category.extensions.contains(&extension))
        });
        let by_type = media_type.and_then(builtin_for_type).and_then(|id| self.get(id));
        by_extension.or(by_type).map_or(OTHER, |category| &category.id)
    }

    pub fn folder(&self, id: &str, download_folder: &Path) -> Option<PathBuf> {
        let category = self.get(id)?;
        let named = || download_folder.join(sanitize(&category.name));
        Some(category.folder.clone().unwrap_or_else(named))
    }
}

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

pub fn builtin_media_types(id: &str) -> &'static [&'static str] {
    BUILTINS
        .iter()
        .find(|builtin| builtin.id == id)
        .map_or(&[], |builtin| builtin.media_types)
}

fn extension_of(name: &str) -> Option<String> {
    let extension = Path::new(name).extension()?.to_str()?;
    Some(extension.to_ascii_lowercase())
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryField {
    /// A job's `category` in `job.add`, `job.update`, or `job.list`.
    Category,
    /// The setting `categories.builtin`.
    Builtin,
    /// The setting `categories.user`.
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRefusal {
    pub field: CategoryField,
    pub path: String,
    pub reason: String,
    pub folder: Option<FolderRule>,
}

impl CategoryRefusal {
    pub fn unknown() -> Self {
        Self {
            field: CategoryField::Category,
            path: "category".to_owned(),
            reason: "is not a category".to_owned(),
            folder: None,
        }
    }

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
