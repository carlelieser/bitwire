//! The client settings each window hands the shell, which only the shell
//! can apply.

use serde::Deserialize;

use crate::notify::content::Switches;

/// As `apps/ui/src/shell.ts` sends them: the notification switches sit
/// beside the other settings, not in an object of their own.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    /// The speed beside the menu bar icon; macOS only.
    pub show_speed: bool,
    /// macOS only.
    pub always_in_dock: bool,
    #[serde(flatten)]
    pub notifications: Switches,
}
