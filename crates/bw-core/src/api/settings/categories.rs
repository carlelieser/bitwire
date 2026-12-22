//! Categories as the settings `categories.builtin` and `categories.user`
//! hold them (FEATURES F-3.3).

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::category::Category;

/// One category: a built-in one, by its fixed id, or one a person made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CategorySetting {
    /// Built in: `documents`, `archives`, `audio`, `video`, `images`,
    /// `programs`, `disk_images`, `other`. Made by a person: 1 to 64
    /// lowercase letters, digits, and `-`, starting with a letter or digit.
    pub id: String,
    /// 1 to 64 characters that are a folder's name as they are, unlike
    /// any other category's name in NFC and ignoring case.
    pub name: String,
    /// Extensions without the dot, matched in any case; at most 64.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Absolute; absent puts its jobs in a folder of its name inside
    /// `storage.default_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

impl From<&Category> for CategorySetting {
    fn from(category: &Category) -> Self {
        Self {
            id: category.id.clone(),
            name: category.name.clone(),
            extensions: category.extensions.clone(),
            folder: category
                .folder
                .as_ref()
                .map(|folder| folder.display().to_string()),
        }
    }
}

impl From<CategorySetting> for Category {
    fn from(setting: CategorySetting) -> Self {
        Self {
            id: setting.id,
            name: setting.name,
            extensions: setting.extensions,
            folder: setting.folder.map(PathBuf::from),
        }
    }
}
