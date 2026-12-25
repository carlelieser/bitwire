//! The client settings each window hands the shell, which only the shell
//! can apply.

use serde::Deserialize;

use crate::notify::content::Switches;

/// Shaped as `apps/ui/src/shell.ts` sends them.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    /// macOS only.
    pub show_speed: bool,
    /// macOS only.
    pub always_in_dock: bool,
    #[serde(flatten)]
    pub notifications: Switches,
}
