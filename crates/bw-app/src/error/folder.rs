use bw_core::api::ErrorField;
use bw_core::folder_rule::FolderRule;

/// A client never words its message from `reason`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRefusal {
    /// `directory`, or the setting's key.
    pub field: ErrorField,
    pub rule: FolderRule,
    pub path: Option<String>,
    pub reason: String,
}

impl std::fmt::Display for FolderRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl FolderRefusal {
    pub(crate) fn not_absolute(reason: String) -> Self {
        Self {
            field: ErrorField::Directory,
            rule: FolderRule::NotAbsolute,
            path: None,
            reason,
        }
    }
}
