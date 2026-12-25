//! A folder the engine refuses, with the rule it breaks.

use bw_core::api::ErrorField;
use bw_core::folder_rule::FolderRule;

/// A refused folder: where it is, the rule it broke, and the engine's
/// reason, which a client never words from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRefusal {
    /// `directory`, or the setting's key.
    pub field: ErrorField,
    pub rule: FolderRule,
    /// Where in the params the folder is, when the call knows.
    pub path: Option<String>,
    pub reason: String,
}

impl std::fmt::Display for FolderRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl FolderRefusal {
    /// A job's or a queue's folder that is not a full path.
    pub(crate) fn not_absolute(reason: String) -> Self {
        Self {
            field: ErrorField::Directory,
            rule: FolderRule::NotAbsolute,
            path: None,
            reason,
        }
    }
}
